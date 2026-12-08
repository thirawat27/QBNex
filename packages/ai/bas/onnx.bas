'===============================================================================
' QBNex Standard Library - onnx ('$IMPORT:'onnx')
'===============================================================================
' Runs trained models saved as ONNX files: what PyTorch (torch.onnx.export),
' TensorFlow (tf2onnx), scikit-learn (skl2onnx) and most other frameworks
' export. Inference only. A model is a handle (a LONG); inputs and outputs are
' tensors from 'tensor'.
'
'   model = Onnx_Load("classifier.onnx")
'   PRINT Onnx_Info$(model)
'   probs = Onnx_Run(model, Tensor_From("[[5.1, 3.5, 1.4, 0.2]]"))
'   Tensor_Print probs
'
' Several inputs or outputs: Onnx_SetInput model, "mask", m, then
' Onnx_RunAll model and Onnx_Output(model, "logits"). An operator the library
' does not run makes Onnx_Load fail with a message that names it. Integer
' inputs (token ids) are given as ordinary tensors of whole numbers.
' Native: not in the web build.
'===============================================================================

'$IMPORT:'tensor'

DECLARE DYNAMIC LIBRARY "qb_ai"
    FUNCTION qb_ml_onnx_load& (BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    SUB qb_ml_onnx_free (BYVAL m AS LONG)
    FUNCTION qb_ml_onnx_info&& (BYVAL m AS LONG)
    FUNCTION qb_ml_onnx_set_input& (BYVAL m AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL t AS LONG)
    FUNCTION qb_ml_onnx_run& (BYVAL m AS LONG, BYVAL t AS LONG)
    FUNCTION qb_ml_onnx_run_all& (BYVAL m AS LONG)
    FUNCTION qb_ml_onnx_output& (BYVAL m AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL index AS LONG)
    FUNCTION qb_ml_onnx_count& (BYVAL m AS LONG, BYVAL kind AS LONG)
    FUNCTION qb_ml_onnx_name&& (BYVAL m AS LONG, BYVAL kind AS LONG, BYVAL i AS LONG)
    FUNCTION qb_ml_onnx_shape&& (BYVAL m AS LONG, BYVAL kind AS LONG, BYVAL i AS LONG)
END DECLARE

' Loads an .onnx file (weights kept in separate files are read from the same
' folder). Returns the model handle.
FUNCTION Onnx_Load& (fileName AS STRING)
    Onnx_Load& = MLx_H&(qb_ml_onnx_load&(_OFFSET(fileName), LEN(fileName)))
END FUNCTION

' Frees a model.
SUB Onnx_Free (model AS LONG)
    qb_ml_onnx_free model
END SUB

' Inputs and outputs with their shapes, the opset, and how many nodes of each
' operator the model has.
FUNCTION Onnx_Info$ (model AS LONG)
    Onnx_Info$ = MLx_Text$(qb_ml_onnx_info&&(model))
END FUNCTION

' Runs the model with x as its first input (other inputs as set with
' Onnx_SetInput) and returns its first output.
FUNCTION Onnx_Run& (model AS LONG, x AS LONG)
    Onnx_Run& = MLx_H&(qb_ml_onnx_run&(model, x))
END FUNCTION

' Sets an input by name ("" is the first input) for Onnx_RunAll or Onnx_Run.
SUB Onnx_SetInput (model AS LONG, inputName AS STRING, x AS LONG)
    DIM r AS LONG
    r = qb_ml_onnx_set_input&(model, _OFFSET(inputName), LEN(inputName), x)
    MLx_Sync
END SUB

' Runs the model on the inputs set with Onnx_SetInput; read the results with
' Onnx_Output or Onnx_OutputAt.
SUB Onnx_RunAll (model AS LONG)
    DIM r AS LONG
    r = qb_ml_onnx_run_all&(model)
    MLx_Sync
END SUB

' An output of the last run, by name, as a new tensor.
FUNCTION Onnx_Output& (model AS LONG, outputName AS STRING)
    Onnx_Output& = MLx_H&(qb_ml_onnx_output&(model, _OFFSET(outputName), LEN(outputName), 0))
END FUNCTION

' Output number index (from 0) of the last run, as a new tensor.
FUNCTION Onnx_OutputAt& (model AS LONG, index AS LONG)
    DIM blank AS STRING
    Onnx_OutputAt& = MLx_H&(qb_ml_onnx_output&(model, _OFFSET(blank), 0, index))
END FUNCTION

FUNCTION Onnx_InputCount& (model AS LONG)
    Onnx_InputCount& = qb_ml_onnx_count&(model, 0)
    MLx_Sync
END FUNCTION

FUNCTION Onnx_OutputCount& (model AS LONG)
    Onnx_OutputCount& = qb_ml_onnx_count&(model, 1)
    MLx_Sync
END FUNCTION

' The name of input number index (from 0).
FUNCTION Onnx_InputName$ (model AS LONG, index AS LONG)
    Onnx_InputName$ = MLx_Text$(qb_ml_onnx_name&&(model, 0, index))
END FUNCTION

' The name of output number index (from 0).
FUNCTION Onnx_OutputName$ (model AS LONG, index AS LONG)
    Onnx_OutputName$ = MLx_Text$(qb_ml_onnx_name&&(model, 1, index))
END FUNCTION

' The shape the model declares for input number index, such as
' "(batch, 3, 224, 224)"; a name stands for a size chosen when it runs.
FUNCTION Onnx_InputShape$ (model AS LONG, index AS LONG)
    Onnx_InputShape$ = MLx_Text$(qb_ml_onnx_shape&&(model, 0, index))
END FUNCTION

FUNCTION Onnx_OutputShape$ (model AS LONG, index AS LONG)
    Onnx_OutputShape$ = MLx_Text$(qb_ml_onnx_shape&&(model, 1, index))
END FUNCTION
